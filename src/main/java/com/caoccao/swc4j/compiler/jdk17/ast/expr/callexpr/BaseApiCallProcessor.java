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

package com.caoccao.swc4j.compiler.jdk17.ast.expr.callexpr;

import com.caoccao.swc4j.ast.expr.Swc4jAstExprOrSpread;
import com.caoccao.swc4j.ast.expr.Swc4jAstTpl;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ArithmeticUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.StringApiUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.List;

/**
 * Base class of the processors for the JavaScript methods of strings, lists and Java arrays.
 */
abstract class BaseApiCallProcessor {
    /**
     * The type descriptor of the functions that compare two elements.
     */
    protected static final String COMPARISON = ConstantJavaType.LJAVA_UTIL_FUNCTION_BI_FUNCTION;
    protected final ByteCodeCompiler compiler;

    /**
     * Constructs a processor with the specified compiler.
     *
     * @param compiler the bytecode compiler
     */
    protected BaseApiCallProcessor(ByteCodeCompiler compiler) {
        this.compiler = compiler;
    }

    /**
     * Evaluate the arguments that a method does not use.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param args        the arguments
     * @param startIndex  the index of the first argument that is not used
     * @throws Swc4jByteCodeCompilerException if an argument cannot be generated
     */
    protected void discardArguments(
            CodeBuilder code, ClassWriter classWriter, List<Swc4jAstExprOrSpread> args, int startIndex)
            throws Swc4jByteCodeCompilerException {
        for (int i = startIndex; i < args.size(); i++) {
            compiler.getExpressionProcessor().generateDiscarded(code, classWriter, args.get(i).getExpr());
        }
    }

    /**
     * Generate the call. The receiver is on the stack.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param call        the call
     * @throws Swc4jByteCodeCompilerException if the method or its arguments are not supported
     */
    abstract void generateCall(CodeBuilder code, ClassWriter classWriter, ApiCall call)
            throws Swc4jByteCodeCompilerException;

    /**
     * Generate an argument that is a function, or null if it is missing.
     *
     * @param code        the code
     * @param classWriter the class writer
     * @param args        the arguments
     * @param index       the index of the argument
     * @param type        the type descriptor of the functional interface
     * @throws Swc4jByteCodeCompilerException if the argument is no function with matching types
     */
    protected void generateFunctionArgument(
            CodeBuilder code, ClassWriter classWriter, List<Swc4jAstExprOrSpread> args, int index, String type)
            throws Swc4jByteCodeCompilerException {
        if (isMissing(args, index)) {
            code.aconst_null();
        } else {
            compiler.getExpressionProcessor().generateValue(code, classWriter, args.get(index).getExpr(), type);
        }
    }

    /**
     * Generate an argument of the type int.
     *
     * @param code         the code
     * @param classWriter  the class writer
     * @param args         the arguments
     * @param index        the index of the argument
     * @param defaultValue the value of a missing or undefined argument
     * @throws Swc4jByteCodeCompilerException if the argument is no number
     */
    protected void generateIntArgument(
            CodeBuilder code,
            ClassWriter classWriter,
            List<Swc4jAstExprOrSpread> args,
            int index,
            int defaultValue) throws Swc4jByteCodeCompilerException {
        if (isMissing(args, index)) {
            CodeGeneratorUtils.loadInt(code, classWriter, defaultValue);
            return;
        }
        ISwc4jAstExpr expr = args.get(index).getExpr();
        String type = compiler.getTypeResolver().inferTypeFromExpr(expr);
        boolean isNullable = type != null && !TypeConversionUtils.isPrimitiveType(type)
                && (ArithmeticUtils.isErased(compiler, type)
                || TypeConversionUtils.isNumericPrimitive(TypeConversionUtils.getPrimitiveType(type)));
        if (ConstantJavaType.ABBR_LONG.equals(type) || ConstantJavaType.ABBR_DOUBLE.equals(type)
                || ConstantJavaType.ABBR_FLOAT.equals(type)) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, expr, ConstantJavaType.ABBR_DOUBLE);
            code.d2i();
        } else if (isNullable) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, expr, ConstantJavaType.LJAVA_LANG_OBJECT);
            CodeGeneratorUtils.loadInt(code, classWriter, defaultValue);
            code.invokestatic(classWriter.getConstantPool().addMethodRef(
                    "com/caoccao/swc4j/compiler/jdk17/ast/utils/NumberApiUtils", "toInt", "(Ljava/lang/Object;I)I"));
        } else {
            compiler.getExpressionProcessor().generateValue(code, classWriter, expr, ConstantJavaType.ABBR_INTEGER);
        }
    }

    /**
     * Generate an argument of the type String. Other values are converted by the rules of JavaScript, so the literal null
     * becomes "null".
     *
     * @param code         the code
     * @param classWriter  the class writer
     * @param args         the arguments
     * @param index        the index of the argument
     * @param defaultValue the value of a missing or undefined argument, or null if the argument is always there
     * @throws Swc4jByteCodeCompilerException if the argument cannot be generated
     */
    protected void generateStringArgument(
            CodeBuilder code,
            ClassWriter classWriter,
            List<Swc4jAstExprOrSpread> args,
            int index,
            String defaultValue) throws Swc4jByteCodeCompilerException {
        if (defaultValue != null && isMissing(args, index)) {
            code.ldc(classWriter.getConstantPool().addString(defaultValue));
            return;
        }
        ISwc4jAstExpr expr = args.get(index).getExpr();
        if (isFunction(expr)) {
            throw getException(expr, "A function cannot be converted to a string argument");
        }
        String type = compiler.getExpressionProcessor().generateAnyValue(code, classWriter, expr);
        if (AstUtils.isStringLiteral(expr)) {
            return;
        }
        if (defaultValue == null || !isNullable(expr, type)) {
            StringApiUtils.convertToString(code, classWriter, type);
            return;
        }
        code.dup();
        List<Integer> presentBranches = List.of(code.getCurrentOffset());
        code.ifnonnull(0);
        code.pop();
        code.ldc(classWriter.getConstantPool().addString(defaultValue));
        List<Integer> endBranches = CodeGeneratorUtils.generateGoto(code);
        CodeGeneratorUtils.patchBranches(code, presentBranches);
        StringApiUtils.convertToString(code, classWriter, type);
        CodeGeneratorUtils.patchBranches(code, endBranches);
    }

    /**
     * Get an exception for a call that is not supported.
     *
     * @param ast     the AST node
     * @param message the message
     * @return the exception
     */
    protected Swc4jByteCodeCompilerException getException(ISwc4jAst ast, String message) {
        return new Swc4jByteCodeCompilerException(
                compiler.getMemory().getScopedSourceCode().getSourceCode(), ast, message);
    }

    /**
     * Get the return type of a method.
     *
     * @param receiverType the type descriptor of the receiver
     * @param methodName   the method name
     * @return the type descriptor or null if the method is not supported
     */
    abstract String getReturnType(String receiverType, String methodName);

    /**
     * Get the type of a result that the class file only knows as an object.
     *
     * @param call the call
     * @return the type or null if it is not known
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    GenericTypeInfo.ElementType getReturnedElementType(ApiCall call) throws Swc4jByteCodeCompilerException {
        return null;
    }

    /**
     * Infer the types of the elements of the result.
     *
     * @param call the call
     * @return the type information or null if the elements are not known
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    GenericTypeInfo inferTypeInfo(ApiCall call) throws Swc4jByteCodeCompilerException {
        return null;
    }

    /**
     * Check if an argument is a function.
     *
     * @param expr the argument
     * @return true for a function literal, the name of a function and a value of a functional interface
     * @throws Swc4jByteCodeCompilerException if the type of the argument cannot be resolved
     */
    protected boolean isFunction(ISwc4jAstExpr expr) throws Swc4jByteCodeCompilerException {
        String type = CallUtils.inferArgument(compiler, expr).type();
        return Argument.TYPE_FUNCTION.equals(type)
                || compiler.getMemory().getScopedFunctionalInterfaceRegistry().getReturnType(type) != null;
    }

    /**
     * Check if an argument is missing or undefined, so that the default value replaces it.
     *
     * @param args  the arguments
     * @param index the index of the argument
     * @return true if the argument has no value
     * @throws Swc4jByteCodeCompilerException if the type of a module variable is not known yet
     */
    protected boolean isMissing(List<Swc4jAstExprOrSpread> args, int index) throws Swc4jByteCodeCompilerException {
        return index >= args.size() || compiler.getTypeResolver().isUndefined(args.get(index).getExpr());
    }

    /**
     * Can an argument be undefined at runtime. The literal null is a value of its own.
     *
     * @param expr the argument
     * @param type the type descriptor of its value
     * @return true : yes, false : no
     */
    protected boolean isNullable(ISwc4jAstExpr expr, String type) {
        return !TypeConversionUtils.isPrimitiveType(type) && !CodeBuilder.TYPE_NULL.equals(type)
                && !(AstUtils.stripParentheses(expr) instanceof Swc4jAstTpl);
    }

    /**
     * A call of a JavaScript method.
     *
     * @param ast                 the call
     * @param receiver            the receiver
     * @param receiverElementType the type of the receiver
     * @param methodName          the method name
     * @param args                the arguments
     * @param targetTypeInfo      the wanted element types of the result or null
     * @param typeArguments       the type arguments of the call, which are empty if it has none
     */
    record ApiCall(
            ISwc4jAst ast,
            ISwc4jAstExpr receiver,
            GenericTypeInfo.ElementType receiverElementType,
            String methodName,
            List<Swc4jAstExprOrSpread> args,
            GenericTypeInfo targetTypeInfo,
            List<GenericTypeInfo.ElementType> typeArguments) {
        /**
         * Get the type descriptor of the receiver.
         *
         * @return the type descriptor
         */
        String receiverType() {
            return receiverElementType.type();
        }
    }
}
