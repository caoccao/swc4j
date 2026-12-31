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

import com.caoccao.swc4j.ast.clazz.Swc4jAstFunction;
import com.caoccao.swc4j.ast.clazz.Swc4jAstFunctionBody;
import com.caoccao.swc4j.ast.clazz.Swc4jAstParam;
import com.caoccao.swc4j.ast.enums.Swc4jAstVarDeclKind;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.pat.Swc4jAstAssignPat;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.ast.pat.Swc4jAstRestPat;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.asm.MethodCode;
import com.caoccao.swc4j.compiler.asm.UnassignedVariableException;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.BindingAnalyzer;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeParameterScope;
import com.caoccao.swc4j.compiler.jdk17.TypeResolver;
import com.caoccao.swc4j.compiler.jdk17.VariableAnalyzer;
import com.caoccao.swc4j.compiler.memory.CapturedVariable;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.utils.JvmNameUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * Finishes the methods of every kind: methods, constructors, static initializers, synthesized overloads,
 * and the methods of lambda classes.
 */
public final class MethodGenerationUtils {
    public static final int ACC_ABSTRACT = 0x0400;
    public static final int ACC_FINAL = 0x0010;
    public static final int ACC_PRIVATE = 0x0002;
    public static final int ACC_PUBLIC = 0x0001;
    public static final int ACC_STATIC = 0x0008;
    public static final int ACC_SYNTHETIC = 0x1000;
    public static final int ACC_VARARGS = 0x0080;

    private MethodGenerationUtils() {
    }

    private static void addAbstractMethod(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            int accessFlags,
            String name,
            String descriptor,
            ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        try {
            classWriter.addAbstractMethod(accessFlags, name, descriptor);
        } catch (IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), ast, e.getMessage(), e);
        }
    }

    /**
     * Finish a method and add it to its class. The local variables come from the current compilation context.
     *
     * @param compiler    the compiler
     * @param classWriter the class writer
     * @param code        the code
     * @param accessFlags the access flags
     * @param name        the method name
     * @param descriptor  the method descriptor
     * @param ast         the AST node to report an error at, or null
     * @throws Swc4jByteCodeCompilerException if a return is missing or the method is not a valid one
     */
    public static void addMethod(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            CodeBuilder code,
            int accessFlags,
            String name,
            String descriptor,
            ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        addMethod(compiler, classWriter, code, accessFlags, name, descriptor, ast,
                compiler.getMemory().getCompilationContext().getLocalVariableTable());
    }

    /**
     * Finish a method and add it to the class.
     *
     * @param compiler           the compiler
     * @param classWriter        the class writer
     * @param code               the code
     * @param accessFlags        the access flags
     * @param name               the method name
     * @param descriptor         the method descriptor
     * @param ast                the AST node to report an error at
     * @param localVariableTable the variables, or null if the method has none with a name
     * @throws Swc4jByteCodeCompilerException if the method cannot be represented in a class file
     */
    public static void addMethod(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            CodeBuilder code,
            int accessFlags,
            String name,
            String descriptor,
            ISwc4jAst ast,
            LocalVariableTable localVariableTable) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        boolean isStatic = (accessFlags & ACC_STATIC) != 0;
        if (code.isEndReachable(cp)) {
            if (!descriptor.endsWith(")" + ConstantJavaType.ABBR_VOID)) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), ast,
                        "Function '" + name + "' has to return a value on every path, but its end can be reached");
            }
            code.returnVoid();
        }
        if (compiler.getOptions().debug()) {
            classWriter.setSourceFileName(compiler.getOptions().sourceFileName());
        }
        boolean hasLocalVariables = compiler.getOptions().debug() && localVariableTable != null;
        if (hasLocalVariables) {
            localVariableTable.closeScopes();
            if (!isStatic) {
                code.endLocalVariable("this", "L" + classWriter.getClassName() + ";", 0, true);
            }
        }
        try {
            MethodCode methodCode = code.build(
                    isStatic,
                    classWriter.getClassName(),
                    name,
                    descriptor,
                    // The debug information names all variables, also those that the code does not reach
                    hasLocalVariables ? localVariableTable.getMaxLocals() : 0,
                    cp,
                    (internalName1, internalName2) ->
                            ClassHierarchyUtils.getCommonSuperClass(compiler, internalName1, internalName2));
            classWriter.addMethod(accessFlags, name, descriptor, methodCode);
        } catch (UnassignedVariableException e) {
            LocalVariable localVariable = localVariableTable == null
                    ? null : localVariableTable.getVariableByIndex(e.getIndex());
            throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), ast, localVariable == null
                    ? "Failed to generate method '" + name + "': " + e.getMessage()
                    : "Variable '" + localVariable.name() + "' is used before it has a value", e);
        } catch (IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), ast,
                    "Failed to generate method '" + name + "': " + e.getMessage(), e);
        }
    }

    /**
     * Check that no required parameter follows an optional one. A parameter with a default value can precede others,
     * because a call can pass undefined for it.
     */
    private static void checkOptionalParameters(ByteCodeCompiler compiler, List<ISwc4jAstPat> pats)
            throws Swc4jByteCodeCompilerException {
        boolean hasOptional = false;
        for (ISwc4jAstPat pat : pats) {
            boolean isOptional = compiler.getTypeResolver().isOptional(pat);
            if (hasOptional && !isOptional && !(pat instanceof Swc4jAstAssignPat || pat instanceof Swc4jAstRestPat)) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), pat,
                        "A required parameter cannot follow an optional parameter");
            }
            hasOptional |= isOptional;
        }
    }

    /**
     * Create the code of a method. It knows the types of the local variables.
     *
     * @param compiler    the compiler
     * @param classWriter the class writer
     * @return the code
     */
    public static CodeBuilder createCodeBuilder(ByteCodeCompiler compiler, ClassWriter classWriter) {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        LocalVariableTable localVariableTable = context.getLocalVariableTable();
        String thisDescriptor = "L" + classWriter.getClassName() + ";";
        CodeBuilder code = new CodeBuilder(classWriter.getConstantPool(), index -> {
            String descriptor = localVariableTable.getTypeByIndex(index);
            return descriptor == null && index == 0 ? thisDescriptor : descriptor;
        });
        if (context.isConstructor() && !context.isStaticContext()) {
            code.beginConstructor(classWriter.getClassName());
        }
        if (compiler.getOptions().debug()) {
            localVariableTable.setCodeBuilder(code);
        }
        return code;
    }

    /**
     * Declare the variables around a class expression as parameters of its constructor.
     *
     * @param compiler          the compiler
     * @param capturedVariables the captured variables
     * @return the slots of the parameters
     */
    public static int[] declareCapturedVariables(ByteCodeCompiler compiler, List<CapturedVariable> capturedVariables) {
        LocalVariableTable localVariableTable =
                compiler.getMemory().getCompilationContext().getLocalVariableTable();
        int[] slots = capturedVariables.stream()
                .mapToInt(captured -> localVariableTable.allocateTemporary(captured.type())).toArray();
        for (int i = 0; i < slots.length; i++) {
            localVariableTable.declareCapturedVariable(capturedVariables.get(i), slots[i]);
        }
        return slots;
    }

    /**
     * Generate the body of a function whose variables are analyzed already.
     *
     * @param compiler       the compiler
     * @param code           the code
     * @param classWriter    the class writer
     * @param stmts          the statements
     * @param returnTypeInfo the return type
     * @throws Swc4jByteCodeCompilerException if a statement cannot be generated
     */
    public static void generateBody(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<ISwc4jAstStmt> stmts,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        generateHoistedVariables(compiler, code, classWriter);
        compiler.getStatementProcessor().generate(code, classWriter, stmts, returnTypeInfo);
    }

    /**
     * Push the value of a parameter that a call omits.
     */
    private static void generateDefaultArgument(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstPat pat,
            GenericTypeInfo.ElementType type) throws Swc4jByteCodeCompilerException {
        if (pat instanceof Swc4jAstAssignPat assignPat) {
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, assignPat.getRight(), type.type(), type.genericTypeInfo());
        } else if (pat instanceof Swc4jAstRestPat) {
            code.iconst(0);
            CodeGeneratorUtils.newArray(code, classWriter, TypeConversionUtils.getArrayElementType(type.type()));
        } else {
            // The parameter is optional
            code.aconst_null();
        }
    }

    /**
     * Generate a method from a function declaration, a method or an accessor, and the overloads for its omitted
     * parameters.
     *
     * @param compiler          the compiler
     * @param classWriter       the class writer
     * @param function          the function
     * @param accessFlags       the access flags
     * @param name              the name in the class file
     * @param declaredFunctions the declared functions with the same name
     * @param ast               the declaration for messages
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateFunction(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            Swc4jAstFunction function,
            int accessFlags,
            String name,
            List<Swc4jAstFunction> declaredFunctions,
            ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        if (function.isAsync() || function.isGenerator()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(compiler), ast,
                    (function.isAsync() ? "Async" : "Generator") + " functions are not supported");
        }
        CompilationContext context = compiler.getMemory().getCompilationContext();
        TypeParameterScope typeParameterScope = function.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        context.pushTypeParameterScope(typeParameterScope);
        try {
            List<ISwc4jAstPat> pats = function.getParams().stream().map(Swc4jAstParam::getPat).toList();
            boolean isStatic = (accessFlags & ACC_STATIC) != 0;
            compiler.getMemory().resetCompilationContext(isStatic);
            Swc4jAstFunctionBody functionBody = function.getBody().orElse(null);
            if (functionBody != null) {
                context.setSharedDeclarations(BindingAnalyzer.findSharedDeclarations(function.getParams(), functionBody));
            }
            boolean shared = functionBody != null && needsSharedEntry(compiler, pats);
            List<GenericTypeInfo.ElementType> types = compiler.getVariableAnalyzer().inferParameterTypes(pats);
            int[] masks = new int[shared ? DefaultMaskUtils.getMaskCount(pats.size()) : 0];
            int[] slots = compiler.getVariableAnalyzer().analyzeParameters(pats, types, List.of(), masks, false);
            ReturnTypeInfo returnTypeInfo = compiler.getClassCollector().getReturnType(function);
            if (returnTypeInfo == null) {
                returnTypeInfo = compiler.getTypeResolver().analyzeReturnType(function, functionBody);
            }
            String descriptor = getDescriptor(compiler, pats, returnTypeInfo);
            if (functionBody == null) {
                addAbstractMethod(compiler, classWriter, getAccessFlags(accessFlags, pats), name, descriptor, ast);
                generateOverloads(compiler, classWriter, pats, returnTypeInfo, accessFlags & ~ACC_ABSTRACT, name,
                        getParameterDescriptors(compiler, declaredFunctions), ast);
                return;
            }
            compiler.getVariableAnalyzer().analyzeVariableDeclarations(functionBody.getStmts());
            CodeBuilder code = createCodeBuilder(compiler, classWriter);
            initializeParameters(compiler, code, classWriter, pats, types, slots, masks,
                    (accessFlags & (ACC_STATIC | ACC_PRIVATE)) == 0);
            generateBody(compiler, code, classWriter, functionBody.getStmts(), returnTypeInfo);
            if (shared) {
                finishSharedEntry(compiler, classWriter, code, pats, types, returnTypeInfo, accessFlags, name,
                        getParameterDescriptors(compiler, declaredFunctions), ast, List.of());
                return;
            }
            addMethod(compiler, classWriter, code, getAccessFlags(accessFlags, pats), name, descriptor, ast);
            generateOverloads(compiler, classWriter, pats, returnTypeInfo, accessFlags, name,
                    getParameterDescriptors(compiler, declaredFunctions), ast);
        } finally {
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
        }
    }

    /**
     * Give the variables that are declared by var their default values, because the function can use them before it
     * reaches the declaration.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     */
    public static void generateHoistedVariables(ByteCodeCompiler compiler, CodeBuilder code, ClassWriter classWriter) {
        for (LocalVariable localVariable :
                compiler.getMemory().getCompilationContext().getLocalVariableTable().getHoistedVariables()) {
            VariableUtils.storeDefaultValue(code, classWriter, localVariable);
        }
    }

    /**
     * Generate the map of the members that a class does not declare. It is created as soon as it is needed.
     *
     * @param compiler    the compiler
     * @param classWriter the class writer
     * @param ast         the declaration for messages
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateIndexedMembers(ByteCodeCompiler compiler, ClassWriter classWriter, ISwc4jAst ast)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String fieldName = JvmNameUtils.getInternalName("members");
        String type = ConstantJavaType.LJAVA_UTIL_MAP;
        classWriter.addInterface("com/caoccao/swc4j/compiler/jdk17/ast/utils/IndexedValue");
        classWriter.addField(ACC_PRIVATE | ACC_SYNTHETIC, fieldName, type);
        int fieldRef = cp.addFieldRef(classWriter.getClassName(), fieldName, type);
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        code.getfield(fieldRef);
        List<Integer> presentBranches = List.of(code.getCurrentOffset());
        code.ifnonnull(0);
        code.aload(0);
        code.aload(0);
        code.invokestatic(cp.addMethodRef("com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils",
                "indexedMembers", "(Lcom/caoccao/swc4j/compiler/jdk17/ast/utils/IndexedValue;)Ljava/util/Map;"));
        code.putfield(fieldRef);
        CodeGeneratorUtils.patchBranches(code, presentBranches);
        code.aload(0);
        code.getfield(fieldRef);
        code.areturn();
        addMethod(compiler, classWriter, code, ACC_PUBLIC | ACC_SYNTHETIC,
                "swc4j$getIndexedMembers", "()" + type, ast, null);
    }

    /**
     * Replace an undefined argument by the default value. A call of an interface or a superclass does not know the default
     * value of the method. A primitive argument always has a value.
     */
    private static void generateMissingArgument(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstAssignPat assignPat,
            GenericTypeInfo.ElementType type,
            int slot) throws Swc4jByteCodeCompilerException {
        TypeResolver typeResolver = compiler.getTypeResolver();
        if (!TypeConversionUtils.isPrimitiveType(type.type())
                && !typeResolver.isNullable(typeResolver.getTypeAnn(assignPat.getLeft()))) {
            code.aload(slot);
            List<Integer> presentBranches = List.of(code.getCurrentOffset());
            code.ifnonnull(0);
            generateDefaultArgument(compiler, code, classWriter, assignPat, type);
            code.astore(slot);
            CodeGeneratorUtils.patchBranches(code, presentBranches);
        }
    }

    /** Defaults and the body must use the same destructured bindings and captured variables. */
    public static boolean needsSharedEntry(ByteCodeCompiler compiler, List<ISwc4jAstPat> pats) {
        return pats.stream().anyMatch(Swc4jAstAssignPat.class::isInstance)
                && pats.stream().map(VariableAnalyzer::getParameterPattern).anyMatch(
                pat -> !(pat instanceof Swc4jAstBindingIdent) || compiler.getMemory().getCompilationContext().isSharedDeclaration(pat));
    }

    /** Allocate cells before an earlier default captures a later binding. Store its value only
     * when parameter initialization reaches the declaration in source order. */
    public static void prepareParameterHolders(ByteCodeCompiler compiler, CodeBuilder code, ClassWriter writer,
                                               List<ISwc4jAstPat> pats) {
        var context = compiler.getMemory().getCompilationContext();
        for (var pat : pats) {
            if (VariableAnalyzer.getParameterPattern(pat) instanceof Swc4jAstBindingIdent id && context.isEarlyDeclaration(id)) {
                var local = context.getLocalVariableTable().getVariable(id.getId().getSym());
                code.iconst(1);
                CodeGeneratorUtils.newArray(code, writer, local.type());
                code.astore(local.holderIndex());
            }
        }
    }

    /** Bind each parameter once, in source order, before evaluating the next initializer. */
    public static void initializeParameters(ByteCodeCompiler compiler, CodeBuilder code, ClassWriter writer,
                                            List<ISwc4jAstPat> pats, List<GenericTypeInfo.ElementType> types,
                                            int[] slots, int[] masks, boolean overridable)
            throws Swc4jByteCodeCompilerException {
        prepareParameterHolders(compiler, code, writer, pats);
        for (int i = 0; i < slots.length; i++) {
            var pat = pats.get(i);
            var type = types.get(i);
            if (pat instanceof Swc4jAstAssignPat assign) {
                if (masks.length > 0) {
                    code.iload(masks[i / DefaultMaskUtils.MASK_SIZE]);
                    CodeGeneratorUtils.loadInt(code, writer, DefaultMaskUtils.getBit(i));
                    code.iand();
                    List<Integer> present = List.of(code.getCurrentOffset());
                    code.ifeq(0);
                    generateDefaultArgument(compiler, code, writer, pat, type);
                    CodeGeneratorUtils.storeVariable(code, slots[i], type.type());
                    List<Integer> end = CodeGeneratorUtils.generateGoto(code);
                    CodeGeneratorUtils.patchBranches(code, present);
                    if (overridable) {
                        generateMissingArgument(compiler, code, writer, assign, type, slots[i]);
                    }
                    CodeGeneratorUtils.patchBranches(code, end);
                } else if (overridable) {
                    generateMissingArgument(compiler, code, writer, assign, type, slots[i]);
                }
            }
            generateParameterNames(compiler, code, writer, pat, type, slots[i]);
        }
    }

    /**
     * Put the body in the masked entry. Every public arity supplies its arguments and omission bits
     * without evaluating a pattern or capturing a parameter in a second frame.
     */
    public static void finishSharedEntry(ByteCodeCompiler compiler, ClassWriter writer, CodeBuilder body,
                                        List<ISwc4jAstPat> pats, List<GenericTypeInfo.ElementType> types,
                                        ReturnTypeInfo result, int flags, String name, Set<String> declared,
                                        ISwc4jAst ast, List<CapturedVariable> captures) throws Swc4jByteCodeCompilerException {
        checkOptionalParameters(compiler, pats);
        boolean constructor = ConstantJavaMethod.METHOD_INIT.equals(name);
        boolean isStatic = (flags & ACC_STATIC) != 0;
        StringBuilder suffix = new StringBuilder();
        captures.forEach(capture -> suffix.append(capture.type()));
        String descriptor = getDescriptor(compiler, pats, result).replace(")",
                DefaultMaskUtils.getMaskedParameters(constructor, pats.size()) + suffix + ")");
        String maskedName = DefaultMaskUtils.getMaskedName(name);
        addMethod(compiler, writer, body, flags | ACC_SYNTHETIC, maskedName, descriptor, ast);
        int target = writer.getConstantPool().addMethodRef(writer.getClassName(), maskedName, descriptor);
        for (int count = 0; count <= pats.size(); count++) {
            if (count < pats.size() && !compiler.getTypeResolver().isOmittable(pats, count)) {
                continue;
            }
            String signature = getDescriptor(compiler, pats.subList(0, count), result);
            if (count < pats.size() && declared.contains(signature.substring(0, signature.indexOf(')') + 1))) {
                continue;
            }
            CodeBuilder code = new CodeBuilder();
            int[] bits = new int[DefaultMaskUtils.getMaskCount(pats.size())];
            int slot = 0;
            if (!isStatic) {
                code.aload(slot++);
            }
            for (int i = 0; i < pats.size(); i++) {
                String type = types.get(i).type();
                if (i < count) {
                    CodeGeneratorUtils.loadParameter(code, slot, type);
                    slot += CodeGeneratorUtils.getSlotSize(type);
                } else if (pats.get(i) instanceof Swc4jAstAssignPat) {
                    CodeGeneratorUtils.loadDefaultValue(code, type);
                    bits[i / DefaultMaskUtils.MASK_SIZE] |= DefaultMaskUtils.getBit(i);
                } else {
                    generateDefaultArgument(compiler, code, writer, pats.get(i), types.get(i));
                }
            }
            for (int mask : bits) {
                CodeGeneratorUtils.loadInt(code, writer, mask);
            }
            if (constructor) {
                code.aconst_null();
            }
            for (var capture : captures) {
                CodeGeneratorUtils.loadParameter(code, slot, capture.type());
                slot += CodeGeneratorUtils.getSlotSize(capture.type());
            }
            if (isStatic) {
                code.invokestatic(target);
            } else {
                code.invokespecial(target);
            }
            CodeGeneratorUtils.generateReturn(code, result);
            addMethod(compiler, writer, code, count == pats.size() ? getAccessFlags(flags, pats) : flags,
                    name, signature.replace(")", suffix + ")"), ast, null);
        }
    }

    private static void generateOverload(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            List<ISwc4jAstPat> pats,
            ReturnTypeInfo returnTypeInfo,
            int accessFlags,
            String name,
            int count,
            boolean isMasked,
            ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        VariableAnalyzer variableAnalyzer = compiler.getVariableAnalyzer();
        boolean isStatic = (accessFlags & ACC_STATIC) != 0;
        boolean isConstructor = ConstantJavaMethod.METHOD_INIT.equals(name);
        compiler.getMemory().resetCompilationContext(isStatic);
        context.setConstructor(isConstructor);
        context.setSharedDeclarations(BindingAnalyzer.findSharedDeclarations(pats, null));
        CodeBuilder code = createCodeBuilder(compiler, classWriter);
        LineNumberUtils.setLineNumber(compiler, code, isMasked ? ast : pats.get(count));
        List<GenericTypeInfo.ElementType> types = new ArrayList<>();
        for (ISwc4jAstPat pat : pats) {
            types.add(compiler.getTypeResolver().extractParameterElementType(pat));
        }
        LocalVariableTable localVariableTable = context.getLocalVariableTable();
        // The slots of the parameters are consecutive, so the omitted values and the holders follow all of them
        int[] slots = new int[pats.size()];
        for (int i = 0; i < count; i++) {
            slots[i] = localVariableTable.allocateTemporary(types.get(i).type());
        }
        int[] maskSlots = new int[isMasked ? DefaultMaskUtils.getMaskCount(pats.size()) : 0];
        for (int i = 0; i < maskSlots.length; i++) {
            maskSlots[i] = localVariableTable.allocateTemporary(ConstantJavaType.ABBR_INTEGER);
        }
        if (isMasked && isConstructor) {
            localVariableTable.allocateTemporary(ConstantJavaType.LJAVA_LANG_VOID);
        }
        List<CapturedVariable> capturedVariables = isConstructor
                ? getCapturedVariables(compiler, classWriter.getClassName()) : List.of();
        int[] capturedSlots = declareCapturedVariables(compiler, capturedVariables);
        localVariableTable.setParameters();
        for (int i = 0; i < pats.size(); i++) {
            ISwc4jAstPat pat = pats.get(i);
            String type = types.get(i).type();
            List<Integer> presentBranches = List.of();
            if (i >= count) {
                slots[i] = localVariableTable.allocateTemporary(type);
            } else if (isMasked && pat instanceof Swc4jAstAssignPat) {
                code.iload(maskSlots[i / DefaultMaskUtils.MASK_SIZE]);
                CodeGeneratorUtils.loadInt(code, classWriter, DefaultMaskUtils.getBit(i));
                code.iand();
                presentBranches = List.of(code.getCurrentOffset());
                code.ifeq(0);
            }
            if (i >= count || !presentBranches.isEmpty()) {
                generateDefaultArgument(compiler, code, classWriter, pat, types.get(i));
                CodeGeneratorUtils.storeVariable(code, slots[i], type);
                CodeGeneratorUtils.patchBranches(code, presentBranches);
            }
            if (!(pat instanceof Swc4jAstRestPat)) {
                // The following default values can use the parameter
                variableAnalyzer.analyzeParameter(pat, types.get(i), slots[i]);
                variableAnalyzer.declareParameterNames(pat, types.get(i));
                generateParameterNames(compiler, code, classWriter, pat, types.get(i), slots[i]);
            }
        }
        if (!isStatic) {
            code.aload(0);
        }
        for (int i = 0; i < pats.size(); i++) {
            CodeGeneratorUtils.loadParameter(code, slots[i], types.get(i).type());
        }
        StringBuilder capturedTypes = new StringBuilder();
        for (int i = 0; i < capturedSlots.length; i++) {
            CodeGeneratorUtils.loadParameter(code, capturedSlots[i], capturedVariables.get(i).type());
            capturedTypes.append(capturedVariables.get(i).type());
        }
        int methodRef = classWriter.getConstantPool().addMethodRef(classWriter.getClassName(), name,
                getDescriptor(compiler, pats, returnTypeInfo).replace(")", capturedTypes + ")"));
        if (isStatic) {
            code.invokestatic(methodRef);
        } else if (isConstructor) {
            code.invokespecial(methodRef);
        } else if (isMasked && (accessFlags & ACC_PRIVATE) == 0) {
            code.iload(maskSlots[0]);
            List<Integer> superBranches = List.of(code.getCurrentOffset());
            code.iflt(0);
            code.invokevirtual(methodRef);
            CodeGeneratorUtils.generateReturn(code, returnTypeInfo);
            CodeGeneratorUtils.patchBranches(code, superBranches);
            code.invokespecial(methodRef);
        } else {
            code.invokevirtual(methodRef);
        }
        CodeGeneratorUtils.generateReturn(code, returnTypeInfo);
        String descriptor = getDescriptor(compiler, pats.subList(0, count), returnTypeInfo).replace(")",
                (isMasked ? DefaultMaskUtils.getMaskedParameters(isConstructor, pats.size()) : "") + capturedTypes + ")");
        addMethod(compiler, classWriter, code, isMasked ? accessFlags | ACC_SYNTHETIC : accessFlags,
                isMasked ? DefaultMaskUtils.getMaskedName(name) : name, descriptor, ast);
    }

    /**
     * Generate the overloads that calculate the values of omitted parameters: one for each count of arguments, and one for
     * undefined arguments before other arguments.
     *
     * @param compiler            the compiler
     * @param classWriter         the class writer
     * @param pats                the parameters
     * @param returnTypeInfo      the return type info
     * @param accessFlags         the access flags
     * @param name                the name in the class file
     * @param declaredDescriptors the parameters of the declared methods with the same name
     * @param ast                 the declaration for messages
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public static void generateOverloads(
            ByteCodeCompiler compiler,
            ClassWriter classWriter,
            List<ISwc4jAstPat> pats,
            ReturnTypeInfo returnTypeInfo,
            int accessFlags,
            String name,
            Set<String> declaredDescriptors,
            ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        checkOptionalParameters(compiler, pats);
        // A call by super has to run this method and not an override, which only this overload can do
        boolean isOverridable = (accessFlags & (ACC_STATIC | ACC_PRIVATE)) == 0
                && !ConstantJavaMethod.METHOD_INIT.equals(name);
        boolean hasInnerDefault = false;
        for (int count = 0; count < pats.size(); count++) {
            hasInnerDefault |= pats.get(count) instanceof Swc4jAstAssignPat && (isOverridable || count < pats.size() - 1);
            if (!compiler.getTypeResolver().isOmittable(pats, count)) {
                continue;
            }
            String descriptor = getDescriptor(compiler, pats.subList(0, count), returnTypeInfo);
            if (!declaredDescriptors.contains(descriptor.substring(0, descriptor.indexOf(')') + 1))) {
                generateOverload(compiler, classWriter, pats, returnTypeInfo, accessFlags, name, count, false, ast);
            }
        }
        if (hasInnerDefault) {
            generateOverload(compiler, classWriter, pats, returnTypeInfo, accessFlags, name, pats.size(), true, ast);
        }
    }

    /**
     * Prepare a parameter for the function body: extract the names of a destructured parameter, and create the
     * holder if closures share the parameter.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param pat         the parameter
     * @param type        the type descriptor of the parameter
     * @param slot        the slot of the parameter
     * @throws Swc4jByteCodeCompilerException if the pattern is not supported
     */
    public static void generateParameterNames(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            ISwc4jAstPat pat,
            GenericTypeInfo.ElementType type,
            int slot) throws Swc4jByteCodeCompilerException {
        ISwc4jAstPat innerPat = VariableAnalyzer.getParameterPattern(pat);
        if (innerPat instanceof Swc4jAstBindingIdent bindingIdent) {
            LocalVariable localVariable = compiler.getMemory().getCompilationContext().getLocalVariableTable()
                    .getVariable(bindingIdent.getId().getSym());
            if (TypeConversionUtils.isArrayDescriptor(type.type())
                    && !TypeConversionUtils.isArrayDescriptor(localVariable.type())) {
                // The function sees the values of a rest parameter as a list
                CodeGeneratorUtils.loadParameter(code, slot, type.type());
                ValueConversionUtils.convert(compiler, code, classWriter, pat, type.type(), localVariable.type());
                code.astore(slot);
            }
            if (compiler.getMemory().getCompilationContext().isEarlyDeclaration(bindingIdent)) {
                CodeGeneratorUtils.loadParameter(code, slot, localVariable.type());
                VariableUtils.storeInHolder(compiler, code, classWriter, bindingIdent, localVariable.name(), localVariable.type());
            } else if (localVariable.needsHolder()) {
                VariableUtils.wrapInHolder(code, classWriter, localVariable);
            }
        } else {
            CodeGeneratorUtils.loadParameter(code, slot, type.type());
            PatternExtractionUtils.generateExtraction(
                    compiler, code, classWriter, innerPat, type, Swc4jAstVarDeclKind.Let);
        }
    }

    /**
     * Prepare all parameters for the function body.
     *
     * @param compiler    the compiler
     * @param code        the code
     * @param classWriter the class writer
     * @param pats        the parameters
     * @param slots       the slots of the parameters
     * @throws Swc4jByteCodeCompilerException if a pattern is not supported
     */
    public static void generateParameterNames(
            ByteCodeCompiler compiler,
            CodeBuilder code,
            ClassWriter classWriter,
            List<ISwc4jAstPat> pats,
            int[] slots) throws Swc4jByteCodeCompilerException {
        for (int i = 0; i < slots.length; i++) {
            generateParameterNames(compiler, code, classWriter, pats.get(i),
                    compiler.getTypeResolver().extractParameterElementType(pats.get(i)), slots[i]);
        }
    }

    /**
     * Add the access flag for variable arguments if the last parameter is a rest parameter.
     *
     * @param accessFlags the access flags
     * @param pats        the patterns of the parameters
     * @return the access flags
     */
    public static int getAccessFlags(int accessFlags, List<ISwc4jAstPat> pats) {
        boolean isVarArgs = !pats.isEmpty() && pats.get(pats.size() - 1) instanceof Swc4jAstRestPat;
        return isVarArgs ? accessFlags | ACC_VARARGS : accessFlags;
    }

    /**
     * Get the variables around a class expression that the class uses.
     *
     * @param compiler     the compiler
     * @param internalName the internal name of the class
     * @return the captured variables
     */
    public static List<CapturedVariable> getCapturedVariables(ByteCodeCompiler compiler, String internalName) {
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        return typeInfo == null ? List.of() : typeInfo.getCapturedVariables();
    }

    /**
     * Get the descriptor of a method.
     *
     * @param compiler       the compiler
     * @param pats           the patterns of the parameters
     * @param returnTypeInfo the return type
     * @return the descriptor
     * @throws Swc4jByteCodeCompilerException if a type is unknown
     */
    public static String getDescriptor(ByteCodeCompiler compiler, List<ISwc4jAstPat> pats, ReturnTypeInfo returnTypeInfo)
            throws Swc4jByteCodeCompilerException {
        StringBuilder descriptor = new StringBuilder("(");
        for (ISwc4jAstPat pat : pats) {
            descriptor.append(compiler.getTypeResolver().extractParameterType(pat));
        }
        return descriptor.append(')').append(TypeConversionUtils.getReturnDescriptor(returnTypeInfo)).toString();
    }

    private static Set<String> getParameterDescriptors(ByteCodeCompiler compiler, List<Swc4jAstFunction> functions)
            throws Swc4jByteCodeCompilerException {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        Set<String> descriptors = new HashSet<>();
        for (Swc4jAstFunction function : functions) {
            TypeParameterScope typeParameterScope = function.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
            context.pushTypeParameterScope(typeParameterScope);
            try {
                String descriptor = getDescriptor(compiler,
                        function.getParams().stream().map(Swc4jAstParam::getPat).toList(),
                        ReturnTypeInfo.of(getSourceCode(compiler), function, ConstantJavaType.ABBR_VOID));
                descriptors.add(descriptor.substring(0, descriptor.indexOf(')') + 1));
            } finally {
                if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                    context.popTypeParameterScope();
                }
            }
        }
        return descriptors;
    }

    private static String getSourceCode(ByteCodeCompiler compiler) {
        return compiler.getMemory().getScopedSourceCode().getSourceCode();
    }
}
