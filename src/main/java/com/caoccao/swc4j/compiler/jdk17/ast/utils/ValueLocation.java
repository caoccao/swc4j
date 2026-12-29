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
import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateName;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdentName;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstParenExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstSuperPropExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.pat.Swc4jAstBindingIdent;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.memory.CompilationContext;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

/**
 * A place that holds a value: a variable, a field, an element of an array or a list, an entry of a map, or a
 * length. Reads, assignments and updates of every kind work on it in the same way.
 * <p>
 * The receiver and the key are evaluated once and stay on the stack as the prefix of the location, which both
 * {@link #generateLoad} and {@link #generateStore} take from the stack.
 */
public abstract class ValueLocation {
    private static final String ARRAY_LIST_API_UTILS =
            ConstantJavaType.COM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_ARRAYLIST_API_UTILS;
    private static final String OBJECT_API_UTILS = "com/caoccao/swc4j/compiler/jdk17/ast/utils/ObjectApiUtils";
    /**
     * The AST node to report an error at.
     */
    protected final ISwc4jAst ast;
    /**
     * The compiler.
     */
    protected final ByteCodeCompiler compiler;
    private final String type;

    private ValueLocation(ByteCodeCompiler compiler, ISwc4jAst ast, String type) {
        this.compiler = compiler;
        this.ast = ast;
        this.type = type;
    }

    /**
     * Get the class that an expression refers to by its name, or by this in a static method.
     *
     * @param compiler the compiler
     * @param expr     the expression
     * @return the internal name of the class, or null if the expression is a value
     */
    public static String getClassReference(ByteCodeCompiler compiler, ISwc4jAstExpr expr) {
        CompilationContext context = compiler.getMemory().getCompilationContext();
        ISwc4jAstExpr innerExpr = AstUtils.stripParentheses(expr);
        if (innerExpr instanceof Swc4jAstThisExpr) {
            return context.isStaticContext() ? context.getLexicalClassInternalName() : null;
        }
        String qualifiedName = AstUtils.extractQualifiedName(innerExpr);
        if (qualifiedName == null) {
            return null;
        }
        int firstDot = qualifiedName.indexOf('.');
        String firstName = firstDot < 0 ? qualifiedName : qualifiedName.substring(0, firstDot);
        if (context.getInferredType(firstName, null) != null) {
            return null; // The name is the one of a variable
        }
        JavaTypeInfo typeInfo = compiler.getMemory().resolveJavaType(qualifiedName);
        return typeInfo == null ? null : typeInfo.getInternalName();
    }

    private static Swc4jByteCodeCompilerException getException(ByteCodeCompiler compiler, ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    private static int getFieldRef(ClassWriter classWriter, MemberResolver.ResolvedField field) {
        return classWriter.getConstantPool().addFieldRef(
                field.owner(), field.fieldInfo().name(), field.fieldInfo().descriptor());
    }

    private static boolean isKeyed(ByteCodeCompiler compiler, String type) {
        return ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_LIST)
                || ClassHierarchyUtils.isAssignable(compiler, type, ConstantJavaType.LJAVA_UTIL_MAP);
    }

    /**
     * Find the location that an expression or an assignment target denotes.
     *
     * @param compiler the compiler
     * @param ast      an identifier, a member expression or a super property
     * @return the location, or null if there is none
     * @throws Swc4jByteCodeCompilerException if a member is not accessible
     */
    public static ValueLocation of(ByteCodeCompiler compiler, ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        if (ast instanceof Swc4jAstParenExpr parenExpr) {
            return of(compiler, AstUtils.stripParentheses(parenExpr));
        }
        if (ast instanceof Swc4jAstBindingIdent bindingIdent) {
            return ofVariable(compiler, ast, bindingIdent.getId().getSym());
        }
        if (ast instanceof Swc4jAstIdent ident) {
            return ofVariable(compiler, ast, ident.getSym());
        }
        if (ast instanceof Swc4jAstMemberExpr memberExpr) {
            return ofMember(compiler, memberExpr);
        }
        return ast instanceof Swc4jAstSuperPropExpr superPropExpr ? ofSuperProperty(compiler, superPropExpr) : null;
    }

    private static ValueLocation ofMember(ByteCodeCompiler compiler, Swc4jAstMemberExpr memberExpr)
            throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr obj = memberExpr.getObj();
        ISwc4jAstExpr keyExpr = memberExpr.getProp() instanceof Swc4jAstComputedPropName computedPropName
                ? computedPropName.getExpr() : null;
        String name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
        boolean isPrivate = memberExpr.getProp() instanceof Swc4jAstPrivateName;
        String memberName = isPrivate ? MemberResolver.getPrivateName(name) : name;
        String classInternalName = getClassReference(compiler, obj);
        if (classInternalName != null) {
            MemberResolver.ResolvedField field = memberName == null ? null
                    : compiler.getMemberResolver().findAccessibleField(memberExpr, classInternalName, memberName);
            if (field != null && !field.fieldInfo().isStatic()) {
                throw getException(compiler, memberExpr, "Field '" + memberName + "' of "
                        + field.owner().replace('/', '.') + " is not static");
            }
            return field == null ? null : new StaticFieldLocation(compiler, memberExpr, field);
        }
        String objType = compiler.getTypeResolver().inferTypeFromExpr(obj);
        if (objType == null) {
            return null;
        }
        if (TypeConversionUtils.isArrayDescriptor(objType)) {
            if (memberExpr.getProp() instanceof Swc4jAstIdentName) {
                return ConstantJavaMethod.METHOD_LENGTH.equals(name)
                        ? new LengthLocation(compiler, memberExpr, obj, objType) : null;
            }
            return keyExpr == null ? null : new ArrayElementLocation(compiler, memberExpr, obj, objType, keyExpr);
        }
        if (!TypeConversionUtils.isObjectDescriptor(objType)) {
            return null;
        }
        boolean isLength = memberExpr.getProp() instanceof Swc4jAstIdentName
                && ConstantJavaMethod.METHOD_LENGTH.equals(name);
        if (isLength && ConstantJavaType.LJAVA_LANG_STRING.equals(objType)) {
            return new LengthLocation(compiler, memberExpr, obj, objType);
        }
        if (!ConstantJavaType.LJAVA_LANG_OBJECT.equals(objType)) {
            String owner = TypeConversionUtils.descriptorToInternalName(objType);
            MemberResolver.ResolvedField field = memberName == null || keyExpr != null && isKeyed(compiler, objType) ? null
                    : compiler.getMemberResolver().findAccessibleField(memberExpr, owner, memberName);
            if (field != null) {
                if (field.fieldInfo().isStatic()) {
                    throw getException(compiler, memberExpr, "Field '" + memberName + "' of "
                            + field.owner().replace('/', '.') + " is static");
                }
                return new FieldLocation(compiler, memberExpr, obj, field);
            }
            if (ClassHierarchyUtils.isAssignable(compiler, objType, ConstantJavaType.LJAVA_UTIL_LIST)) {
                if (isLength) {
                    return new LengthLocation(compiler, memberExpr, obj, objType);
                }
                return keyExpr == null ? null : new ListElementLocation(compiler, memberExpr, obj, keyExpr);
            }
            if (isPrivate || !ClassHierarchyUtils.isAssignable(compiler, objType, ConstantJavaType.LJAVA_UTIL_MAP)) {
                return null;
            }
        }
        return isPrivate ? null : new EntryLocation(compiler, memberExpr, obj, objType, keyExpr, name);
    }

    private static ValueLocation ofSuperProperty(ByteCodeCompiler compiler, Swc4jAstSuperPropExpr superPropExpr)
            throws Swc4jByteCodeCompilerException {
        String fieldName = AstUtils.extractSuperPropertyName(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), superPropExpr);
        CompilationContext context = compiler.getMemory().getCompilationContext();
        String currentClass = context.getLexicalClassInternalName();
        if (currentClass == null) {
            throw getException(compiler, superPropExpr, "super property access outside of class context");
        }
        String superClass = ClassHierarchyUtils.getSuperClass(compiler, currentClass);
        MemberResolver.ResolvedField field = superClass == null ? null
                : compiler.getMemberResolver().findAccessibleField(superPropExpr, superClass, fieldName);
        if (field == null) {
            throw getException(compiler, superPropExpr, "Field not found in super hierarchy: " + fieldName);
        }
        if (field.fieldInfo().isStatic()) {
            return new StaticFieldLocation(compiler, superPropExpr, field);
        }
        if (context.isStaticContext()) {
            throw getException(compiler, superPropExpr, "Field '" + fieldName + "' is not static");
        }
        return new FieldLocation(compiler, superPropExpr, null, field);
    }

    private static ValueLocation ofVariable(ByteCodeCompiler compiler, ISwc4jAst ast, String name) {
        String type = compiler.getMemory().getCompilationContext().getInferredType(name, null);
        return type == null ? null : new VariableLocation(compiler, ast, name, type);
    }

    /**
     * Check that a value can be assigned to the location.
     *
     * @throws Swc4jByteCodeCompilerException if the location is read only
     */
    public void checkAssignable() throws Swc4jByteCodeCompilerException {
    }

    /**
     * Duplicate the value on the stack below the prefix of the location.
     *
     * @param code      the code builder
     * @param valueType the type of the value
     */
    public void generateDuplicate(CodeBuilder code, String valueType) {
        boolean isCategory2 = CodeGeneratorUtils.getSlotSize(valueType) == 2;
        switch (getPrefixSize()) {
            case 0 -> {
                if (isCategory2) {
                    code.dup2();
                } else {
                    code.dup();
                }
            }
            case 1 -> {
                if (isCategory2) {
                    code.dup2_x1();
                } else {
                    code.dup_x1();
                }
            }
            default -> {
                if (isCategory2) {
                    code.dup2_x2();
                } else {
                    code.dup_x2();
                }
            }
        }
    }

    /**
     * Duplicate the prefix on the stack, so that the location can be read and written.
     *
     * @param code the code builder
     */
    public void generateDuplicatePrefix(CodeBuilder code) {
        switch (getPrefixSize()) {
            case 0 -> {
            }
            case 1 -> code.dup();
            default -> code.dup2();
        }
    }

    /**
     * Generate the key or the index of the location, if it has one.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @throws Swc4jByteCodeCompilerException if the key cannot be generated
     */
    public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
    }

    /**
     * Load the value. The prefix is on the stack.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     */
    public abstract void generateLoad(CodeBuilder code, ClassWriter classWriter);

    /**
     * Generate the receiver of the location, if it has one.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @throws Swc4jByteCodeCompilerException if the receiver cannot be generated
     */
    public void generateReceiver(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
    }

    /**
     * Store the value on the stack, which has the type of the location. The prefix is below it.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @throws Swc4jByteCodeCompilerException if the value cannot be stored
     */
    public abstract void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException;

    /**
     * Generate the receiver, the key and the read of the value.
     *
     * @param code        the code builder
     * @param classWriter the class writer
     * @throws Swc4jByteCodeCompilerException if the receiver or the key cannot be generated
     */
    public void generateValue(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
        generateReceiver(code, classWriter);
        generateKey(code, classWriter);
        generateLoad(code, classWriter);
    }

    /**
     * Get the number of slots that the receiver and the key take on the stack.
     *
     * @return 0, 1 or 2
     */
    public int getPrefixSize() {
        return 0;
    }

    /**
     * Get the type of the values that the location holds.
     *
     * @return the descriptor
     */
    public String getType() {
        return type;
    }

    /**
     * Tell if the location is an element or an entry, which can hold any object.
     *
     * @return true for the elements of lists and the entries of maps
     */
    public boolean isErased() {
        return false;
    }

    private static final class ArrayElementLocation extends ElementLocation {
        private ArrayElementLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                ISwc4jAstExpr obj,
                String arrayType,
                ISwc4jAstExpr keyExpr) {
            super(compiler, ast, obj, arrayType, keyExpr, TypeConversionUtils.getArrayElementType(arrayType));
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            CodeGeneratorUtils.loadArrayElement(code, getType());
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            CodeGeneratorUtils.storeArrayElement(code, getType());
        }
    }

    private abstract static class ElementLocation extends ReceiverLocation {
        private final ISwc4jAstExpr keyExpr;

        private ElementLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                ISwc4jAstExpr obj,
                String objType,
                ISwc4jAstExpr keyExpr,
                String type) {
            super(compiler, ast, obj, objType, type);
            this.keyExpr = keyExpr;
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            String keyType = compiler.getExpressionProcessor().generateValue(code, classWriter, keyExpr, null);
            if (ConstantJavaType.LJAVA_LANG_STRING.equals(keyType)) {
                code.invokestatic(classWriter.getConstantPool().addMethodRef(ConstantJavaType.JAVA_LANG_INTEGER,
                        ConstantJavaMethod.METHOD_PARSE_INT, ConstantJavaDescriptor.LJAVA_LANG_STRING__I));
            } else {
                ValueConversionUtils.convert(
                        compiler, code, classWriter, keyExpr, keyType, ConstantJavaType.ABBR_INTEGER);
            }
        }

        @Override
        public int getPrefixSize() {
            return 2;
        }
    }

    /**
     * An entry of a map, or a member of an object whose type is erased.
     */
    private static final class EntryLocation extends ReceiverLocation {
        private final boolean isMap;
        private final ISwc4jAstExpr keyExpr;
        private final String name;

        private EntryLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                ISwc4jAstExpr obj,
                String objType,
                ISwc4jAstExpr keyExpr,
                String name) {
            super(compiler, ast, obj, objType, ConstantJavaType.LJAVA_LANG_OBJECT);
            isMap = !ConstantJavaType.LJAVA_LANG_OBJECT.equals(objType);
            this.keyExpr = keyExpr;
            this.name = name;
        }

        @Override
        public void generateKey(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            if (keyExpr == null) {
                code.ldc(classWriter.getConstantPool().addString(name));
            } else {
                compiler.getExpressionProcessor().generateValue(
                        code, classWriter, keyExpr, ConstantJavaType.LJAVA_LANG_OBJECT);
            }
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            var cp = classWriter.getConstantPool();
            if (isMap) {
                code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP, ConstantJavaMethod.METHOD_GET,
                        ConstantJavaDescriptor.LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT), 2);
            } else {
                code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "getMember",
                        "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;"));
            }
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            var cp = classWriter.getConstantPool();
            if (isMap) {
                code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_MAP, "put",
                        ConstantJavaDescriptor.LJAVA_LANG_OBJECT_LJAVA_LANG_OBJECT__LJAVA_LANG_OBJECT), 3);
                code.pop();
            } else {
                code.invokestatic(cp.addMethodRef(OBJECT_API_UTILS, "setMember",
                        "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)V"));
            }
        }

        @Override
        public int getPrefixSize() {
            return 2;
        }

        @Override
        public boolean isErased() {
            return true;
        }
    }

    private static final class FieldLocation extends ReceiverLocation {
        private final MemberResolver.ResolvedField field;

        private FieldLocation(
                ByteCodeCompiler compiler,
                ISwc4jAst ast,
                ISwc4jAstExpr obj,
                MemberResolver.ResolvedField field) {
            super(compiler, ast, obj, "L" + field.owner() + ";", field.fieldInfo().descriptor());
            this.field = field;
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            code.getfield(getFieldRef(classWriter, field));
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            code.putfield(getFieldRef(classWriter, field));
        }
    }

    /**
     * The length of an array, a list or a string.
     */
    private static final class LengthLocation extends ReceiverLocation {
        private LengthLocation(ByteCodeCompiler compiler, ISwc4jAst ast, ISwc4jAstExpr obj, String objType) {
            super(compiler, ast, obj, objType, ConstantJavaType.ABBR_INTEGER);
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            if (TypeConversionUtils.isArrayDescriptor(objType)) {
                throw getException(compiler, ast, "Cannot set length on Java array - array size is fixed");
            }
            if (ConstantJavaType.LJAVA_LANG_STRING.equals(objType)) {
                throw getException(compiler, ast, "Cannot set the length of a string");
            }
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            var cp = classWriter.getConstantPool();
            if (TypeConversionUtils.isArrayDescriptor(objType)) {
                code.arraylength();
            } else if (ConstantJavaType.LJAVA_LANG_STRING.equals(objType)) {
                code.invokevirtual(cp.addMethodRef(ConstantJavaType.JAVA_LANG_STRING,
                        ConstantJavaMethod.METHOD_LENGTH, ConstantJavaDescriptor.__I));
            } else {
                code.invokeinterface(cp.addInterfaceMethodRef(ConstantJavaType.JAVA_UTIL_LIST,
                        ConstantJavaMethod.METHOD_SIZE, ConstantJavaDescriptor.__I), 1);
            }
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ARRAY_LIST_API_UTILS, "setLength", "(Ljava/util/List;I)V"));
        }
    }

    private static final class ListElementLocation extends ElementLocation {
        private ListElementLocation(
                ByteCodeCompiler compiler, ISwc4jAst ast, ISwc4jAstExpr obj, ISwc4jAstExpr keyExpr) {
            super(compiler, ast, obj, ConstantJavaType.LJAVA_UTIL_LIST, keyExpr, ConstantJavaType.LJAVA_LANG_OBJECT);
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ARRAY_LIST_API_UTILS, ConstantJavaMethod.METHOD_GET, "(Ljava/util/List;I)Ljava/lang/Object;"));
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    ARRAY_LIST_API_UTILS, ConstantJavaMethod.METHOD_SET, "(Ljava/util/List;ILjava/lang/Object;)V"));
        }

        @Override
        public boolean isErased() {
            return true;
        }
    }

    private abstract static class ReceiverLocation extends ValueLocation {
        /**
         * The type that the receiver needs to have.
         */
        protected final String objType;
        private final ISwc4jAstExpr obj;

        private ReceiverLocation(
                ByteCodeCompiler compiler, ISwc4jAst ast, ISwc4jAstExpr obj, String objType, String type) {
            super(compiler, ast, type);
            this.obj = obj;
            this.objType = objType;
        }

        @Override
        public void generateReceiver(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            if (obj == null) {
                ThisUtils.loadThis(compiler, code, classWriter);
            } else {
                compiler.getExpressionProcessor().generateValue(code, classWriter, obj, objType);
            }
        }

        @Override
        public int getPrefixSize() {
            return 1;
        }
    }

    private static final class StaticFieldLocation extends ValueLocation {
        private final MemberResolver.ResolvedField field;

        private StaticFieldLocation(ByteCodeCompiler compiler, ISwc4jAst ast, MemberResolver.ResolvedField field) {
            super(compiler, ast, field.fieldInfo().descriptor());
            this.field = field;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(field.owner());
            if (typeInfo != null && typeInfo.isEnum()) {
                throw getException(compiler, ast, "Cannot assign to a member of enum " + field.owner().replace('/', '.'));
            }
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            code.getstatic(getFieldRef(classWriter, field));
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) {
            code.putstatic(getFieldRef(classWriter, field));
        }
    }

    private static final class VariableLocation extends ValueLocation {
        private final String name;

        private VariableLocation(ByteCodeCompiler compiler, ISwc4jAst ast, String name, String type) {
            super(compiler, ast, type);
            this.name = name;
        }

        @Override
        public void checkAssignable() throws Swc4jByteCodeCompilerException {
            CompilationContext context = compiler.getMemory().getCompilationContext();
            VariableUtils.checkAssignable(compiler, ast, name,
                    context.getLocalVariableTable().getVariable(name), context.getCapturedVariable(name));
        }

        @Override
        public void generateLoad(CodeBuilder code, ClassWriter classWriter) {
            VariableUtils.loadVariable(compiler, code, classWriter, name);
        }

        @Override
        public void generateStore(CodeBuilder code, ClassWriter classWriter) throws Swc4jByteCodeCompilerException {
            VariableUtils.storeInHolder(compiler, code, classWriter, ast, name, getType());
        }
    }
}
