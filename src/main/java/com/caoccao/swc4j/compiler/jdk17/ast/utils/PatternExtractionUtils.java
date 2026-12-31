/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.utils;

import com.caoccao.swc4j.ast.clazz.Swc4jAstComputedPropName;
import com.caoccao.swc4j.ast.clazz.Swc4jAstKeyValueProp;
import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstArrayLit;
import com.caoccao.swc4j.ast.expr.lit.Swc4jAstObjectLit;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstObjectPatProp;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.pat.*;
import com.caoccao.swc4j.ast.stmt.Swc4jAstUsingDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstVarDeclarator;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo.ElementType;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.PendingTypeException;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Optional;

/**
 * Extracts the values of destructuring patterns in declarations, assignments, parameters, loops and catch clauses.
 * <p>
 * An array pattern reads lists, Java arrays, strings and all other iterable values. An object pattern reads maps,
 * and the fields and properties of other objects. The analysis declares the variables with {@link #declare}, which
 * uses the same types as the extraction.
 */
public final class PatternExtractionUtils {
    private static final String ARRAY_LIST_API_UTILS =
            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAYLIST_API_UTILS;
    private static final String OBJECT_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils";
    private static final ElementType OBJECT = new ElementType(ConstantJavaType.LJAVA_LANG_OBJECT, null);

    private PatternExtractionUtils() {
    }

    /** Check known elements before destructuring erases their literal types. */
    public static void checkConstants(ByteCodeCompiler compiler, ISwc4jAstPat pattern, ISwc4jAstExpr value)
            throws Swc4jByteCodeCompilerException {
        var expr = AstUtils.stripParentheses(value);
        if (pattern instanceof Swc4jAstAssignPat assign) {
            checkConstants(compiler, assign.getLeft(), expr);
        } else if (pattern instanceof Swc4jAstArrayPat array
                && expr instanceof Swc4jAstArrayLit literal) {
            var items = LiteralTypeUtils.getElements(compiler, literal.getElems());
            for (int i = 0; i < Math.min(items.size(), array.getElems().size()) && !items.get(i).isRepeated(); i++) {
                if (items.get(i).expr() != null && array.getElems().get(i).isPresent()) {
                    checkConstants(compiler, array.getElems().get(i).get(), items.get(i).expr());
                }
            }
        } else if (pattern instanceof Swc4jAstObjectPat object
                && expr instanceof Swc4jAstObjectLit literal) {
            var members = new HashMap<String, ISwc4jAstExpr>();
            for (var prop : literal.getProps()) {
                if (prop instanceof Swc4jAstKeyValueProp pair && AstUtils.extractMemberName(prop) != null) {
                    members.put(AstUtils.extractMemberName(prop), pair.getValue());
                } else {
                    members.clear();
                }
            }
            for (var prop : object.getProps()) {
                if (prop instanceof Swc4jAstAssignPatProp assign) {
                    var item = members.get(assign.getKey().getId().getSym());
                    if (item != null) {
                        checkConstants(compiler, assign.getKey(), item);
                    }
                } else if (prop instanceof Swc4jAstKeyValuePatProp pair) {
                    var item = members.get(AstUtils.extractPropertyName(pair.getKey()));
                    if (item != null) {
                        checkConstants(compiler, pair.getValue(), item);
                    }
                }
            }
        } else if (pattern instanceof Swc4jAstBindingIdent || pattern instanceof ISwc4jAstExpr) {
            var location = ValueLocation.ofTarget(compiler, pattern);
            if (location != null) {
                LiteralTypeUtils.checkConstant(compiler, expr, location.getElementType());
            }
        }
    }

    private static void addBindingIdents(ISwc4jAstPat pat, List<Swc4jAstBindingIdent> bindingIdents) {
        if (pat instanceof Swc4jAstBindingIdent bindingIdent) {
            bindingIdents.add(bindingIdent);
        } else if (pat instanceof Swc4jAstAssignPat assignPat) {
            addBindingIdents(assignPat.getLeft(), bindingIdents);
        } else if (pat instanceof Swc4jAstRestPat restPat) {
            addBindingIdents(restPat.getArg(), bindingIdents);
        } else if (pat instanceof Swc4jAstArrayPat arrayPat) {
            arrayPat.getElems().forEach(elem -> elem.ifPresent(elemPat -> addBindingIdents(elemPat, bindingIdents)));
        } else if (pat instanceof Swc4jAstObjectPat objectPat) {
            for (ISwc4jAstObjectPatProp prop : objectPat.getProps()) {
                if (prop instanceof Swc4jAstAssignPatProp assignPatProp) {
                    bindingIdents.add(assignPatProp.getKey());
                } else if (prop instanceof Swc4jAstKeyValuePatProp keyValuePatProp) {
                    addBindingIdents(keyValuePatProp.getValue(), bindingIdents);
                } else if (prop instanceof Swc4jAstRestPat restPat) {
                    addBindingIdents(restPat.getArg(), bindingIdents);
                }
            }
        }
    }

    /**
     * Declare the variables of a pattern.
     *
     * @param compiler   the compiler
     * @param pat        the name or the pattern
     * @param sourceType the type of the value that the pattern reads
     * @param kind       the kind of the declaration
     * @throws Swc4jByteCodeCompilerException if a type cannot be resolved
     */
    public static void declare(
            ByteCodeCompiler compiler, ISwc4jAstPat pat, ElementType sourceType, Swc4jAstVarDeclKind kind)
            throws Swc4jByteCodeCompilerException {
        if (TypeResolver.TYPE_PENDING.equals(sourceType.type()) && !(pat instanceof Swc4jAstBindingIdent)) {
            // The types of all variables depend on a function whose type is being inferred
            List<Swc4jAstBindingIdent> bindingIdents = new ArrayList<>();
            addBindingIdents(pat, bindingIdents);
            for (Swc4jAstBindingIdent bindingIdent : bindingIdents) {
                compiler.getVariableAnalyzer().declareVariable(
                        bindingIdent, sourceType.type(), LocalVariable.Details.EMPTY, kind);
            }
        } else if (pat instanceof Swc4jAstBindingIdent bindingIdent) {
            ElementType elementType = getSourceType(compiler, pat, sourceType);
            compiler.getVariableAnalyzer().declareVariable(bindingIdent, elementType.type(),
                    new LocalVariable.Details(elementType.genericTypeInfo(), null, null), kind);
        } else if (pat instanceof Swc4jAstAssignPat assignPat) {
            declare(compiler, assignPat.getLeft(), sourceType, kind);
        } else if (pat instanceof Swc4jAstArrayPat arrayPat) {
            ElementType arrayType = getPatternType(compiler, pat, sourceType);
            for (int i = 0; i < arrayPat.getElems().size(); i++) {
                Optional<ISwc4jAstPat> elem = arrayPat.getElems().get(i);
                if (elem.isPresent()) {
                    boolean isRest = elem.get() instanceof Swc4jAstRestPat;
                    declare(compiler, isRest ? ((Swc4jAstRestPat) elem.get()).getArg() : elem.get(),
                            isRest ? getRestType(compiler, arrayType, null) : getDefaultedType(compiler, getArrayElementType(
                                    compiler, arrayType, i, isAnnotated(compiler, pat)), elem.get(), Optional.empty()), kind);
                }
            }
        } else if (pat instanceof Swc4jAstObjectPat objectPat) {
            ElementType objectType = getPatternType(compiler, pat, sourceType);
            for (ISwc4jAstObjectPatProp prop : objectPat.getProps()) {
                if (prop instanceof Swc4jAstRestPat restPat) {
                    declare(compiler, restPat.getArg(), getRestType(compiler, objectType, objectPat), kind);
                } else {
                    Property property = Property.of(compiler, prop);
                    GenericTypeInfo.ElementType propertyType =
                            getPropertyType(compiler, objectType, property, isAnnotated(compiler, pat));
                    declare(compiler, property.pat,
                            getDefaultedType(compiler, propertyType, property.pat, property.defaultExpr), kind);
                }
            }
        }
    }

    /**
     * Extract the values of the array pattern. The array or the iterable value is on the stack.
     */
    private static void generateArrayPattern(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstArrayPat arrayPat,
            ElementType sourceType,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String type = sourceType.type();
        if (!ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_LIST)) {
            if (!ArithmeticUtils.isErased(compiler, type) && !ConstantJavaType.LJAVA_LANG_STRING.equals(type)
                    && IterationUtils.getIterationType(compiler, type) == null) {
                throw getException(compiler, arrayPat, "An array pattern cannot read a value of the type "
                        + TypeConversionUtils.descriptorToTypeName(type));
            }
            code.invokestatic(cp.addMethodRef(
                    ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAY_STATIC_API_UTILS,
                    "toList", "(Ljava/lang/Object;)Ljava/util/List;"));
        }
        ElementType arrayType = getPatternType(compiler, arrayPat, sourceType);
        int listSlot = compiler.getMemory().getCompilationContext().getLocalVariableTable()
                .allocateTemporary(ConstantJavaType.LJAVA_UTIL_LIST);
        code.astore(listSlot);
        int index = 0;
        for (Optional<ISwc4jAstPat> optionalPat : arrayPat.getElems()) {
            if (optionalPat.isPresent()) {
                ISwc4jAstPat pat = optionalPat.get();
                code.aload(listSlot);
                CodeGeneratorUtils.loadInt(code, classWriter, index);
                if (pat instanceof Swc4jAstRestPat restPat) {
                    code.invokestatic(cp.addMethodRef(
                            ARRAY_LIST_API_UTILS, "rest", "(Ljava/util/List;I)Ljava/util/ArrayList;"));
                    generateElement(compiler, code, classWriter, restPat.getArg(), getRestType(compiler, arrayType, null), kind);
                } else {
                    // An element that does not exist is undefined
                    code.invokestatic(cp.addMethodRef(
                            ARRAY_LIST_API_UTILS, "elementAt", "(Ljava/util/List;I)Ljava/lang/Object;"));
                    ElementType elementType =
                            getArrayElementType(compiler, arrayType, index, isAnnotated(compiler, arrayPat));
                    generateErasedElement(compiler, code, classWriter, pat, kind == null ? elementType
                            : getDefaultedType(compiler, elementType, pat, Optional.empty()), Optional.empty(), kind);
                }
            }
            index++;
        }
    }

    private static void generateDefaultValue(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstExpr defaultExpr,
            ElementType type) throws Swc4jByteCodeCompilerException {
        code.dup();
        List<Integer> presentBranches = List.of(code.getCurrentOffset());
        code.ifnonnull(0);
        code.pop();
        compiler.getExpressionProcessor().generateValue(
                code, classWriter, defaultExpr, type.getBoxedType(), type.genericTypeInfo());
        CodeGeneratorUtils.patchBranches(code, presentBranches);
    }

    /**
     * Store the value on the stack in the variable, the member or the nested pattern.
     */
    private static void generateElement(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstPat pat,
            ElementType valueType,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        String type = valueType.type();
        if (pat instanceof Swc4jAstAssignPat assignPat) {
            if (!TypeConversionUtils.isPrimitiveType(type)) {
                generateDefaultValue(compiler, code, classWriter, assignPat.getRight(), valueType);
            }
            generateElement(compiler, code, classWriter, assignPat.getLeft(), valueType, kind);
        } else if (pat instanceof Swc4jAstArrayPat arrayPat) {
            generateArrayPattern(compiler, code, classWriter, arrayPat, valueType, kind);
        } else if (pat instanceof Swc4jAstObjectPat objectPat) {
            generateObjectPattern(compiler, code, classWriter, objectPat, valueType, kind);
        } else if (kind == null) {
            generateStore(compiler, code, classWriter, pat, type);
        } else if (pat instanceof Swc4jAstBindingIdent bindingIdent) {
            ElementType elementType = getSourceType(compiler, pat, valueType);
            LocalVariable localVariable = compiler.getVariableAnalyzer().declareVariable(bindingIdent, elementType.type(),
                    new LocalVariable.Details(elementType.genericTypeInfo(), null, null), kind);
            ValueConversionUtils.convert(compiler, code, classWriter, pat, type, localVariable.type());
            VariableUtils.storeDeclaredValue(compiler, code, classWriter, bindingIdent, localVariable);
        } else {
            throw getException(compiler, pat,
                    "The element of the pattern is not supported: " + AstUtils.getSourceText(compiler, pat));
        }
    }

    /**
     * Store an element of a list or a map, which is an object and null if it does not exist.
     */
    private static void generateErasedElement(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstPat pat,
            ElementType elementType,
            Optional<ISwc4jAstExpr> defaultExpr,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        // The default value has to replace null before the value is converted to a primitive type
        if (pat instanceof Swc4jAstAssignPat assignPat) {
            generateErasedElement(compiler, code, classWriter, assignPat.getLeft(), elementType,
                    Optional.of(assignPat.getRight()), kind);
            return;
        }
        if (defaultExpr.isPresent()) {
            generateDefaultValue(compiler, code, classWriter, defaultExpr.get(), elementType);
            if (OBJECT.equals(elementType) && ArithmeticUtils.isFloatingPoint(
                    compiler.getTypeResolver().inferTypeFromExpr(defaultExpr.get()))) {
                code.invokestatic(classWriter.getConstantPool().addMethodRef(
                        OBJECT_API_UTILS, "widenInteger", "(Ljava/lang/Object;)Ljava/lang/Object;"));
            }
        }
        ValueConversionUtils.convertElement(compiler, code, classWriter, pat, elementType.type());
        generateElement(compiler, code, classWriter, pat, elementType, kind);
    }

    /**
     * Extract the values of a pattern. The value that it reads is on the stack.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param pat         the pattern, the name or the member
     * @param sourceType  the type of the value
     * @param kind        the kind of the declaration, null for an assignment to existing variables and members
     * @throws Swc4jByteCodeCompilerException if the pattern is not supported
     */
    public static void generateExtraction(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstPat pat,
            ElementType sourceType,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        generateElement(compiler, code, classWriter, pat, sourceType, kind);
    }

    private static void generateObjectPattern(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstObjectPat objectPat,
            ElementType sourceType,
            Swc4jAstVarDeclKind kind) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        var localVariableTable = compiler.getMemory().getCompilationContext().getLocalVariableTable();
        String type = sourceType.type();
        if (TypeConversionUtils.isPrimitiveType(type)) {
            throw getException(compiler, objectPat, "An object pattern cannot read a value of the type "
                    + TypeConversionUtils.descriptorToTypeName(type));
        }
        ElementType objectType = getPatternType(compiler, objectPat, sourceType);
        // The runtime helper reads the members of maps and of instances
        boolean isMap = isMap(compiler, objectType.type());
        boolean isTypedMap = !ConstantJavaType.LJAVA_LANG_OBJECT.equals(objectType.type())
                && objectType.genericTypeInfo() != null && !objectType.genericTypeInfo().isRecord();
        int objectSlot = localVariableTable.allocateTemporary(type);
        code.astore(objectSlot);
        boolean hasRest = objectPat.getProps().stream().anyMatch(prop -> prop instanceof Swc4jAstRestPat);
        List<Integer> keySlots = new ArrayList<>();
        for (ISwc4jAstObjectPatProp prop : objectPat.getProps()) {
            if (prop instanceof Swc4jAstRestPat restPat) {
                generateObjectRest(code, classWriter, objectSlot, keySlots);
                generateElement(compiler, code, classWriter, restPat.getArg(), getRestType(compiler, objectType, objectPat), kind);
                continue;
            }
            Property property = Property.of(compiler, prop);
            ElementType valueType = getPropertyType(compiler, objectType, property, isAnnotated(compiler, objectPat));
            ElementType propertyType = kind == null ? valueType
                    : getDefaultedType(compiler, valueType, property.pat, property.defaultExpr);
            if (!isMap) {
                ValueLocation location = getLocation(compiler, objectType, property,
                        (receiverCode, receiverClassWriter) -> receiverCode.aload(objectSlot));
                location.generateValue(code, classWriter);
                ValueConversionUtils.convert(
                        compiler, code, classWriter, prop, location.getType(), propertyType.type());
                if (property.defaultExpr.isPresent() && !TypeConversionUtils.isPrimitiveType(propertyType.type())) {
                    generateDefaultValue(compiler, code, classWriter, property.defaultExpr.get(), propertyType);
                }
                generateElement(compiler, code, classWriter, property.pat, propertyType, kind);
                if (hasRest) {
                    int keySlot = localVariableTable.allocateTemporary(ConstantJavaType.LJAVA_LANG_OBJECT);
                    code.ldc(cp.addString(property.name));
                    code.astore(keySlot);
                    keySlots.add(keySlot);
                }
                continue;
            }
            code.aload(objectSlot);
            generatePropertyKey(compiler, code, classWriter, property, objectType.genericTypeInfo());
            if (hasRest) {
                // The rest element does not contain the property. The key is evaluated once.
                int keySlot = localVariableTable.allocateTemporary(ConstantJavaType.LJAVA_LANG_OBJECT);
                code.dup();
                code.astore(keySlot);
                keySlots.add(keySlot);
            }
            if (isTypedMap) {
                code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP,
                        ConstantJavaMethod.METHOD_GET, ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT), 2);
            } else {
                code.invokestatic(cp.addMethodRef(
                        OBJECT_API_UTILS, "getMember", "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;"));
            }
            generateErasedElement(
                    compiler, code, classWriter, property.pat, propertyType, property.defaultExpr, kind);
        }
    }

    /**
     * Push a new object with the members that the other parts of a pattern do not read.
     */
    private static void generateObjectRest(
            CodeBuilder code, ClassWriter classWriter, int objectSlot, List<Integer> keySlots) {
        code.aload(objectSlot);
        CodeGeneratorUtils.loadInt(code, classWriter, keySlots.size());
        CodeGeneratorUtils.newArray(code, classWriter, ConstantJavaType.LJAVA_LANG_OBJECT);
        for (int i = 0; i < keySlots.size(); i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            code.aload(keySlots.get(i));
            code.aastore();
        }
        code.invokestatic(classWriter.getConstantPool().addMethodRef(
                OBJECT_API_UTILS, "getRest", "(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/util/LinkedHashMap;"));
    }

    private static void generatePropertyKey(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Property property,
            GenericTypeInfo genericTypeInfo) throws Swc4jByteCodeCompilerException {
        String keyType = genericTypeInfo == null ? null : genericTypeInfo.getKeyType();
        if (property.keyExpr != null && (property.name == null
                || TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(keyType)))) {
            // Without declared keys, an object literal has string keys
            ValueLocation.generateRecordKey(compiler, code, classWriter, property.keyExpr,
                    keyType == null ? ConstantJavaType.LJAVA_LANG_STRING : keyType);
        } else {
            code.ldc(classWriter.getConstantPool().addString(property.name));
        }
    }

    /**
     * Assign the value on the stack to an existing variable or to a member.
     */
    private static void generateStore(
            ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter, ISwc4jAst target, String type)
            throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.ofTarget(compiler, target);
        if (location == null) {
            throw getException(compiler, target, "The target of the assignment is not supported: "
                    + AstUtils.getSourceText(compiler, target));
        }
        location.checkAssignable();
        // A variable whose type was inferred adapts to the type of the value
        compiler.getMemory().getInferredTypes().widen(location.getInferredDeclaration(), location.getType(), type);
        location.convertAssignedValue(code, classWriter, target, type);
        if (location.getPrefixSize() > 0) {
            // The receiver and the key have to be below the value
            int slot = compiler.getMemory().getCompilationContext().getLocalVariableTable()
                    .allocateTemporary(location.getType());
            CodeGeneratorUtils.storeVariable(code, slot, location.getType());
            location.generateReceiver(code, classWriter);
            location.generateKey(code, classWriter);
            CodeGeneratorUtils.loadParameter(code, slot, location.getType());
        }
        location.generateStore(code, classWriter);
    }

    private static ElementType getArrayElementType(
            ByteCodeCompiler compiler, ElementType arrayType, int index, boolean isAnnotated) {
        if (arrayType.genericTypeInfo() != null && arrayType.genericTypeInfo().isArray()) {
            ElementType elementType = arrayType.genericTypeInfo().getElementType(index);
            return elementType == null ? OBJECT : isAnnotated ? elementType
                    : new ElementType(elementType.getBoxedType(), elementType.genericTypeInfo());
        }
        if (TypeConversionUtils.isArrayDescriptor(arrayType.type())) {
            return new ElementType(TypeConversionUtils.getWrapperType(
                    TypeConversionUtils.getArrayElementType(arrayType.type())), null);
        }
        return ConstantJavaType.LJAVA_LANG_STRING.equals(arrayType.type())
                || IterationUtils.isStringEnum(compiler, arrayType.type())
                ? new ElementType(ConstantJavaType.LJAVA_LANG_STRING, null) : OBJECT;
    }

    /**
     * Get the names that a statement declares, also those in patterns.
     *
     * @param stmt the statement
     * @return the names, which are empty if the statement is no declaration
     */
    public static List<Swc4jAstBindingIdent> getDeclaredNames(ISwc4jAstStmt stmt) {
        List<Swc4jAstBindingIdent> bindingIdents = new ArrayList<>();
        if (stmt instanceof Swc4jAstVarDecl varDecl) {
            varDecl.getDecls().forEach(declarator -> addBindingIdents(declarator.getName(), bindingIdents));
        } else if (stmt instanceof Swc4jAstUsingDecl usingDecl) {
            usingDecl.getDecls().forEach(declarator -> addBindingIdents(declarator.getName(), bindingIdents));
        }
        return bindingIdents;
    }

    /**
     * Get the names that a declarator declares.
     *
     * @param declarator the declarator
     * @return the names
     */
    public static List<Swc4jAstBindingIdent> getDeclaredNames(Swc4jAstVarDeclarator declarator) {
        List<Swc4jAstBindingIdent> bindingIdents = new ArrayList<>();
        addBindingIdents(declarator.getName(), bindingIdents);
        return bindingIdents;
    }

    /**
     * Get the type of a variable with a default value, which can have another type than the value that it replaces.
     */
    private static ElementType getDefaultedType(
            ByteCodeCompiler compiler, ElementType type, ISwc4jAstPat pat, Optional<ISwc4jAstExpr> defaultExpr)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstPat target = pat instanceof Swc4jAstAssignPat assignPat ? assignPat.getLeft() : pat;
        ISwc4jAstExpr expr = pat instanceof Swc4jAstAssignPat assignPat ? assignPat.getRight() : defaultExpr.orElse(null);
        if (expr == null || !(target instanceof Swc4jAstBindingIdent) || isAnnotated(compiler, target)
                || OBJECT.equals(type) || type.genericTypeInfo() != null || LiteralUtils.isConvertible(compiler, expr, type.type())) {
            return type;
        }
        try {
            return compiler.getTypeResolver().getCommonType(
                    new ElementType(type.getBoxedType(), type.genericTypeInfo()),
                    compiler.getTypeResolver().inferElementType(expr));
        } catch (PendingTypeException e) {
            return type;
        }
    }

    private static Swc4jByteCodeCompilerException getException(ByteCodeCompiler compiler, ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get the location of a property of an object that is no map.
     */
    private static ValueLocation getLocation(
            ByteCodeCompiler compiler, ElementType type, Property property, ValueLocation.CodePart receiver)
            throws Swc4jByteCodeCompilerException {
        ValueLocation location = ValueLocation.ofMember(
                compiler, property.ast, type, property.name, property.keyExpr, receiver);
        if (location == null) {
            throw getException(compiler, property.ast, "The type " + TypeConversionUtils.descriptorToTypeName(type.type())
                    + " has no property " + (property.name == null ? "with a calculated name" : property.name));
        }
        return location;
    }

    /**
     * Get the type of the value that an array pattern or an object pattern reads. The type of the value is more precise
     * than any and unknown.
     */
    private static ElementType getPatternType(ByteCodeCompiler compiler, ISwc4jAstPat pat, ElementType sourceType)
            throws Swc4jByteCodeCompilerException {
        ElementType patternType = getSourceType(compiler, pat, sourceType);
        return compiler.getTypeResolver().toVisibleType(
                ArithmeticUtils.isUnknown(compiler, patternType) ? sourceType : patternType);
    }

    private static ElementType getPropertyType(
            ByteCodeCompiler compiler, ElementType objectType, Property property, boolean isAnnotated)
            throws Swc4jByteCodeCompilerException {
        if (isMap(compiler, objectType.type())) {
            GenericTypeInfo objectTypeInfo = objectType.genericTypeInfo();
            ElementType elementType = objectTypeInfo == null ? null
                    : objectTypeInfo.getMembers() != null ? objectTypeInfo.getMembers().get(property.name)
                    : objectTypeInfo.isRecord() ? objectTypeInfo.getElementType() : null;
            // An entry can be missing, and only an annotation of the pattern promises that it exists
            return elementType == null ? OBJECT
                    : isAnnotated && property.defaultExpr.isEmpty() ? elementType
                    : new ElementType(elementType.getBoxedType(), elementType.genericTypeInfo());
        }
        // A property of an instance has the type of its field or getter
        ValueLocation location = getLocation(compiler, objectType, property, (code, classWriter) -> {
        });
        return location.getElementType();
    }

    /**
     * Get the type of a rest element, which has the remaining elements of an array or the remaining entries of an
     * object.
     */
    private static ElementType getRestType(
            ByteCodeCompiler compiler, ElementType sourceType, Swc4jAstObjectPat objectPat)
            throws Swc4jByteCodeCompilerException {
        GenericTypeInfo typeInfo = sourceType.genericTypeInfo();
        if (objectPat == null) {
            return new ElementType(ConstantJavaType.LJAVA_UTIL_ARRAYLIST,
                    typeInfo != null && typeInfo.isArray() && !typeInfo.isTuple() ? typeInfo : null);
        }
        if (typeInfo == null || !typeInfo.isRecord()) {
            TypeResolver resolver = compiler.getTypeResolver();
            var members = new LinkedHashMap<>(resolver.getMemberTypes(sourceType, false));
            typeInfo = null;
            if (!members.isEmpty()) {
                for (ISwc4jAstObjectPatProp prop : objectPat.getProps()) {
                    if (!(prop instanceof Swc4jAstRestPat)) {
                        members.remove(Property.of(compiler, prop).name);
                    }
                }
                var optional = new HashSet<>(resolver.getOptionalMembers(sourceType));
                optional.retainAll(members.keySet());
                typeInfo = GenericTypeInfo.ofObject(List.of(members, optional), () -> members, () -> optional);
            }
        }
        return new ElementType(ConstantJavaType.LJAVA_UTIL_LINKEDHASHMAP, typeInfo);
    }

    /**
     * Get the type of a value that a pattern reads. An annotation of the pattern is more exact.
     */
    private static ElementType getSourceType(ByteCodeCompiler compiler, ISwc4jAstPat pat, ElementType sourceType)
            throws Swc4jByteCodeCompilerException {
        var typeAnn = compiler.getTypeResolver().getTypeAnn(pat);
        return typeAnn.isEmpty() ? sourceType : compiler.getTypeResolver().toValueType(typeAnn);
    }

    private static boolean isAnnotated(ByteCodeCompiler compiler, ISwc4jAstPat pat) {
        return compiler.getTypeResolver().getTypeAnn(pat).isPresent();
    }

    /**
     * Check if an object pattern reads the entries of a map. A value whose type is erased is a map as well, because
     * this is how the compiler creates objects without a class.
     */
    private static boolean isMap(ByteCodeCompiler compiler, String type) {
        return ConstantJavaType.LJAVA_LANG_OBJECT.equals(type)
                || ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_MAP);
    }

    /**
     * A property in an object pattern.
     *
     * @param ast         the property
     * @param name        the name, or null if the program calculates it
     * @param keyExpr     the key if it is no identifier
     * @param pat         the variable, the member or the pattern that gets the value
     * @param defaultExpr the default value
     */
    private record Property(
            ISwc4jAstObjectPatProp ast,
            String name,
            ISwc4jAstExpr keyExpr,
            ISwc4jAstPat pat,
            Optional<ISwc4jAstExpr> defaultExpr) {
        private static Property of(ByteCodeCompiler compiler, ISwc4jAstObjectPatProp prop)
                throws Swc4jByteCodeCompilerException {
            if (prop instanceof Swc4jAstAssignPatProp assignPatProp) {
                return new Property(prop, assignPatProp.getKey().getId().getSym(), null,
                        assignPatProp.getKey(), assignPatProp.getValue());
            }
            if (prop instanceof Swc4jAstKeyValuePatProp keyValuePatProp) {
                ISwc4jAstPat pat = keyValuePatProp.getValue();
                Optional<ISwc4jAstExpr> defaultExpr = Optional.empty();
                if (pat instanceof Swc4jAstAssignPat assignPat) {
                    pat = assignPat.getLeft();
                    defaultExpr = Optional.of(assignPat.getRight());
                }
                ISwc4jAstExpr keyExpr = keyValuePatProp.getKey() instanceof Swc4jAstComputedPropName computedPropName
                        ? computedPropName.getExpr() : keyValuePatProp.getKey() instanceof ISwc4jAstExpr expr ? expr : null;
                return new Property(
                        prop, AstUtils.extractPropertyName(keyValuePatProp.getKey()), keyExpr, pat, defaultExpr);
            }
            throw getException(compiler, prop,
                    "The property of the pattern is not supported: " + AstUtils.getSourceText(compiler, prop));
        }
    }
}
